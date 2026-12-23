import 'dart:async';
import 'dart:convert';
import 'package:flutter/foundation.dart';
import 'package:http/http.dart' as http;
import '../models/vehicle_model.dart';
import 'background_alert_service.dart';

class ApiService {
  // Mode Server Backend JEJAKKU (DEMO) agar langsung menerima data live dari ESP32
  static bool useLocalDatabase = false;

  // Timeout standar untuk request API jika terhubung ke server eksternal
  static const Duration requestTimeout = Duration(seconds: 7);

  // Base URL otomatis mengarah ke backend cloud Heroku JEJAKKU
  static String get defaultBaseUrl {
    return 'https://jejakku-rust-f221326a2a39.herokuapp.com';
  }

  static String baseUrl = defaultBaseUrl;

  // Session Token & User
  static String? token;
  static Map<String, dynamic>? currentUser;

  // Header dengan pencegahan cache agar koordinat selalu real-time
  static Map<String, String> get _headers => {
        'Content-Type': 'application/json',
        'Cache-Control': 'no-cache, no-store, must-revalidate',
        'Pragma': 'no-cache',
        if (token != null) 'Authorization': 'Bearer $token',
      };

  // Penyimpanan dalam memori untuk mode prototipe mandiri tanpa koneksi server

  static final List<Map<String, dynamic>> _localUsers = [
    {
      'id': 1,
      'username': 'aryacahyo',
      'email': 'arya@jejakku.com',
      'password': 'password123',
      'name': 'Arya Cahyo',
    },
  ];

  static final List<Map<String, dynamic>> _localVehicles = [
    {
      'id': 1,
      'user_id': 1,
      'name': 'Honda Vario 160',
      'plate': 'AB 1234 XY',
      'isMotor': true,
      'status': 'connected',
      'lastPosition': {
        'lat': -7.7705,
        'lng': 110.3776,
        'address': 'Kawasan Bundaran UGM, Sleman, Yogyakarta',
        'timestamp': DateTime.now().toIso8601String(),
      },
    },
    {
      'id': 2,
      'user_id': 1,
      'name': 'Toyota Avanza',
      'plate': 'AB 5678 CD',
      'isMotor': false,
      'status': 'connected',
      'lastPosition': {
        'lat': -7.7492,
        'lng': 110.3855,
        'address': 'Jl. Ring Road Utara, Depok, Sleman',
        'timestamp': DateTime.now().toIso8601String(),
      },
    },
  ];

  static final Map<int, List<Map<String, dynamic>>> _localPositions = {
    1: [
      {
        'id': 1,
        'vehicle_id': 1,
        'lat': -7.7956,
        'lng': 110.3695,
        'address': 'Jl. Malioboro, Danurejan, Yogyakarta',
        'timestamp': DateTime.now()
            .subtract(const Duration(minutes: 15))
            .toIso8601String(),
      },
      {
        'id': 2,
        'vehicle_id': 1,
        'lat': -7.7828,
        'lng': 110.3670,
        'address': 'Tugu Pal Putih, Jetis, Yogyakarta',
        'timestamp': DateTime.now()
            .subtract(const Duration(minutes: 8))
            .toIso8601String(),
      },
      {
        'id': 3,
        'vehicle_id': 1,
        'lat': -7.7705,
        'lng': 110.3776,
        'address': 'Kawasan Bundaran UGM, Sleman, Yogyakarta',
        'timestamp': DateTime.now().toIso8601String(),
      },
    ],
    2: [
      {
        'id': 4,
        'vehicle_id': 2,
        'lat': -7.7569,
        'lng': 110.3784,
        'address': 'Jl. Kaliurang KM 5, Sleman, Yogyakarta',
        'timestamp': DateTime.now()
            .subtract(const Duration(minutes: 10))
            .toIso8601String(),
      },
      {
        'id': 5,
        'vehicle_id': 2,
        'lat': -7.7492,
        'lng': 110.3855,
        'address': 'Jl. Ring Road Utara, Depok, Sleman',
        'timestamp': DateTime.now().toIso8601String(),
      },
    ],
  };

  // Helper untuk formatting pesan error jaringan
  static Exception handleNetworkError(dynamic e, String action) {
    if (e is TimeoutException) {
      return Exception(
        'Koneksi timeout ($baseUrl). Pastikan backend aktif atau beralih ke Mode Database HP.',
      );
    }
    final msg = e.toString();
    if (msg.contains('SocketException') ||
        msg.contains('Connection refused') ||
        msg.contains('Failed host lookup') ||
        msg.contains('ClientException')) {
      return Exception(
        'Gagal terhubung ke $baseUrl. Silakan gunakan Mode Database HP agar presentasi lancar tanpa server.',
      );
    }
    if (e is Exception) return e;
    return Exception('$action gagal: $e');
  }

  static Future<Map<String, dynamic>> login({
    required String username,
    required String password,
  }) async {
    // Mode Database Lokal HP (Offline Prototype)
    if (useLocalDatabase) {
      await Future<void>.delayed(const Duration(milliseconds: 300));
      final cleanUser = username.trim().toLowerCase();
      final user = _localUsers.cast<Map<String, dynamic>?>().firstWhere(
            (u) =>
                u != null &&
                u['username'].toString().toLowerCase() == cleanUser &&
                u['password'] == password,
            orElse: () => null,
          );

      if (user != null) {
        token = 'jwt_local_hp_session_${user['id']}';
        currentUser = Map<String, dynamic>.from(user);
        return {
          'success': true,
          'token': token,
          'user': currentUser,
        };
      } else {
        throw Exception(
          'Username atau kata sandi salah. Akun demo bawaan: aryacahyo / password123',
        );
      }
    }

    // Mode Server API Eksternal
    try {
      final url = Uri.parse('$baseUrl/api/auth/login');
      final response = await http
          .post(
            url,
            headers: {'Content-Type': 'application/json'},
            body: jsonEncode({
              'username': username.trim(),
              'password': password,
            }),
          )
          .timeout(requestTimeout);

      final data = jsonDecode(response.body) as Map<String, dynamic>;

      if (response.statusCode == 200 && data['success'] == true) {
        token = data['token'] as String?;
        currentUser = data['user'] as Map<String, dynamic>?;
        BackgroundAlertService.syncConfig(baseUrl: baseUrl, token: token);
        return data;
      } else {
        throw Exception(
            data['message'] ?? 'Login gagal. Periksa username dan password.');
      }
    } catch (e) {
      throw handleNetworkError(e, 'Login');
    }
  }

  static Future<Map<String, dynamic>> register({
    required String username,
    required String email,
    required String password,
    String? name,
  }) async {
    if (useLocalDatabase) {
      await Future<void>.delayed(const Duration(milliseconds: 300));
      final cleanUser = username.trim().toLowerCase();
      final exists = _localUsers.any(
        (u) => u['username'].toString().toLowerCase() == cleanUser,
      );
      if (exists) {
        throw Exception('Username "$username" sudah terdaftar di database.');
      }

      final newId = _localUsers.length + 1;
      final newUser = {
        'id': newId,
        'username': username.trim(),
        'email': email.trim(),
        'password': password,
        'name': name?.trim() ?? username.trim(),
      };
      _localUsers.add(newUser);
      return {
        'success': true,
        'message': 'Pendaftaran berhasil di database lokal HP.',
        'user': newUser,
      };
    }

    try {
      final url = Uri.parse('$baseUrl/api/auth/register');
      final response = await http
          .post(
            url,
            headers: {'Content-Type': 'application/json'},
            body: jsonEncode({
              'username': username.trim(),
              'email': email.trim(),
              'password': password,
              'name': name?.trim() ?? username.trim(),
            }),
          )
          .timeout(requestTimeout);

      final data = jsonDecode(response.body) as Map<String, dynamic>;

      if (response.statusCode == 201 && data['success'] == true) {
        return data;
      } else {
        throw Exception(data['message'] ?? 'Registrasi gagal.');
      }
    } catch (e) {
      throw handleNetworkError(e, 'Registrasi');
    }
  }

  static Future<Map<String, dynamic>> updateProfile({
    required String name,
    required String email,
    String? phone,
  }) async {
    if (useLocalDatabase) {
      await Future<void>.delayed(const Duration(milliseconds: 200));
      currentUser = {
        ...?currentUser,
        'name': name,
        'email': email,
        'phone': phone,
      };
      final userId = currentUser?['id'];
      final idx = _localUsers.indexWhere((u) => u['id'] == userId);
      if (idx != -1) {
        _localUsers[idx]['name'] = name;
        _localUsers[idx]['email'] = email;
        _localUsers[idx]['phone'] = phone;
      }
      return {'success': true, 'user': currentUser};
    }

    try {
      final url = Uri.parse('$baseUrl/api/user/profile');
      final response = await http
          .put(
            url,
            headers: _headers,
            body: jsonEncode({
              'name': name,
              'email': email,
              'phone': phone,
            }),
          )
          .timeout(requestTimeout);

      final data = jsonDecode(response.body) as Map<String, dynamic>;
      if (response.statusCode == 200 && data['success'] == true) {
        currentUser = (data['user'] as Map<String, dynamic>?) ?? {
          ...?currentUser,
          'name': name,
          'email': email,
        };
        return {'success': true, 'user': data['user']};
      }
      currentUser = {
        ...?currentUser,
        'name': name,
        'email': email,
      };
      return {'success': true, 'user': currentUser};
    } catch (_) {
      currentUser = {
        ...?currentUser,
        'name': name,
        'email': email,
      };
      return {'success': true, 'user': currentUser};
    }
  }

  static Future<List<VehicleModel>> getVehicles() async {
    if (useLocalDatabase) {
      await Future<void>.delayed(const Duration(milliseconds: 200));
      return _localVehicles.map((item) => VehicleModel.fromJson(item)).toList();
    }

    try {
      final ts = DateTime.now().millisecondsSinceEpoch;
      final url = Uri.parse('$baseUrl/api/vehicles?_t=$ts');
      var response =
          await http.get(url, headers: _headers).timeout(requestTimeout);
      if (response.statusCode == 401 && token != null) {
        token = null;
        response =
            await http.get(url, headers: _headers).timeout(requestTimeout);
      }

      if (response.statusCode == 200) {
        final data = jsonDecode(response.body) as Map<String, dynamic>;
        if (data['success'] == true && data['vehicles'] is List) {
          BackgroundAlertService.syncConfig(baseUrl: baseUrl, token: token);
          return (data['vehicles'] as List)
              .map((item) => VehicleModel.fromJson(item as Map<String, dynamic>))
              .toList();
        }
      }
      throw Exception('Gagal memuat data kendaraan dari server');
    } catch (e) {
      throw handleNetworkError(e, 'Memuat armada');
    }
  }

  static Future<VehicleModel> addVehicle({
    required String name,
    required String plate,
    required bool isMotor,
    String status = 'connected',
  }) async {
    if (useLocalDatabase) {
      await Future<void>.delayed(const Duration(milliseconds: 250));
      int maxId = 0;
      for (final v in _localVehicles) {
        final vid = v['id'] as int? ?? 0;
        if (vid > maxId) maxId = vid;
      }
      final newId = maxId + 1;

      // Buat lokasi awal di area Yogyakarta
      final initialPosition = {
        'lat': -7.7828 + (newId * 0.005),
        'lng': 110.3670 + (newId * 0.004),
        'address': 'Area Yogyakarta (Siap Dipantau)',
        'timestamp': DateTime.now().toIso8601String(),
      };

      final newMap = {
        'id': newId,
        'user_id': currentUser?['id'] ?? 1,
        'name': name.trim(),
        'plate': plate.trim().toUpperCase(),
        'isMotor': isMotor,
        'status': status,
        'lastPosition': initialPosition,
      };

      _localVehicles.add(newMap);
      _localPositions[newId] = [
        {
          'id': DateTime.now().millisecondsSinceEpoch % 100000,
          'vehicle_id': newId,
          ...initialPosition,
        }
      ];

      return VehicleModel.fromJson(newMap);
    }

    try {
      final url = Uri.parse('$baseUrl/api/vehicles');
      final response = await http
          .post(
            url,
            headers: _headers,
            body: jsonEncode({
              'name': name.trim(),
              'plate': plate.trim().toUpperCase(),
              'isMotor': isMotor,
              'status': status,
            }),
          )
          .timeout(requestTimeout);

      final data = jsonDecode(response.body) as Map<String, dynamic>;

      if (response.statusCode == 201 && data['success'] == true) {
        return VehicleModel.fromJson(data['vehicle'] as Map<String, dynamic>);
      } else {
        throw Exception(data['message'] ?? 'Gagal menambahkan kendaraan');
      }
    } catch (e) {
      throw handleNetworkError(e, 'Tambah armada');
    }
  }

  static Future<bool> deleteVehicle(int id) async {
    if (useLocalDatabase) {
      await Future<void>.delayed(const Duration(milliseconds: 200));
      _localVehicles.removeWhere((v) => v['id'] == id);
      _localPositions.remove(id);
      return true;
    }

    try {
      final url = Uri.parse('$baseUrl/api/vehicles/$id');
      final response =
          await http.delete(url, headers: _headers).timeout(requestTimeout);

      if (response.statusCode == 200) {
        final data = jsonDecode(response.body);
        return data['success'] == true;
      }
      return false;
    } catch (e) {
      throw handleNetworkError(e, 'Hapus armada');
    }
  }

  static Future<Map<String, dynamic>?> getLatestPosition(int vehicleId) async {
    if (useLocalDatabase) {
      final history = _localPositions[vehicleId];
      if (history != null && history.isNotEmpty) {
        return history.last;
      }
      return null;
    }

    try {
      final ts = DateTime.now().millisecondsSinceEpoch;
      final url = Uri.parse('$baseUrl/api/positions/$vehicleId?_t=$ts');
      var response =
          await http.get(url, headers: _headers).timeout(requestTimeout);
      if (response.statusCode == 401 && token != null) {
        token = null;
        response =
            await http.get(url, headers: _headers).timeout(requestTimeout);
      }

      if (response.statusCode == 200) {
        final data = jsonDecode(response.body) as Map<String, dynamic>;
        if (data['success'] == true) {
          return data['position'] as Map<String, dynamic>?;
        }
      }
      return null;
    } catch (e) {
      debugPrint('Error getLatestPosition: $e');
      return null;
    }
  }

  static Future<List<Map<String, dynamic>>> getPositionHistory(
    int vehicleId, {
    int limit = 50,
  }) async {
    if (useLocalDatabase) {
      await Future<void>.delayed(const Duration(milliseconds: 200));
      final history = _localPositions[vehicleId] ?? [];
      if (history.length > limit) {
        return history.sublist(history.length - limit);
      }
      return List<Map<String, dynamic>>.from(history);
    }

    try {
      final ts = DateTime.now().millisecondsSinceEpoch;
      final url = Uri.parse(
        '$baseUrl/api/positions/$vehicleId/history?limit=$limit&_t=$ts',
      );
      var response =
          await http.get(url, headers: _headers).timeout(requestTimeout);
      if (response.statusCode == 401 && token != null) {
        token = null;
        response =
            await http.get(url, headers: _headers).timeout(requestTimeout);
      }

      if (response.statusCode == 200) {
        final data = jsonDecode(response.body) as Map<String, dynamic>;
        if (data['success'] == true && data['history'] is List) {
          return (data['history'] as List)
              .map((e) => e as Map<String, dynamic>)
              .toList();
        }
      }
      return [];
    } catch (e) {
      debugPrint('Error getPositionHistory: $e');
      return [];
    }
  }

  static Future<bool> updatePosition({
    required int vehicleId,
    required double lat,
    required double lng,
    String? address,
  }) async {
    if (useLocalDatabase) {
      final newPos = {
        'id': DateTime.now().millisecondsSinceEpoch % 100000,
        'vehicle_id': vehicleId,
        'lat': lat,
        'lng': lng,
        'address': address ?? 'Area Terpantau Yogyakarta',
        'timestamp': DateTime.now().toIso8601String(),
      };

      _localPositions.putIfAbsent(vehicleId, () => []);
      _localPositions[vehicleId]!.add(newPos);

      // Update last position di vehicle
      for (final v in _localVehicles) {
        if (v['id'] == vehicleId) {
          v['lastPosition'] = newPos;
          break;
        }
      }
      return true;
    }

    try {
      final url = Uri.parse('$baseUrl/api/positions');
      final response = await http
          .post(
            url,
            headers: _headers,
            body: jsonEncode({
              'vehicleId': vehicleId,
              'lat': lat,
              'lng': lng,
              'address': address,
            }),
          )
          .timeout(requestTimeout);

      if (response.statusCode == 201 || response.statusCode == 200) {
        final data = jsonDecode(response.body) as Map<String, dynamic>;
        return data['success'] == true;
      }
      return false;
    } catch (e) {
      debugPrint('Error updatePosition: $e');
      return false;
    }
  }

  // Kirim perintah kontrol IoT ke perangkat ESP32 melalui antrean server
  static Future<bool> _sendVehicleControl(int vehicleId, String action,
      [Map<String, dynamic>? body]) async {
    if (useLocalDatabase) return true;
    try {
      final url = Uri.parse('$baseUrl/api/vehicles/$vehicleId/$action');
      final response = await http
          .post(url, headers: _headers, body: jsonEncode(body ?? {}))
          .timeout(requestTimeout);
      if (response.statusCode == 200) {
        final data = jsonDecode(response.body) as Map<String, dynamic>;
        return data['success'] == true;
      }
      return false;
    } catch (e) {
      debugPrint('Error $action: $e');
      return false;
    }
  }

  static Future<Map<String, dynamic>?> getTrackingBundle(
    int vehicleId, {
    int limit = 150,
  }) async {
    if (useLocalDatabase) {
      final hist = await getPositionHistory(vehicleId, limit: limit);
      return {'history': hist, 'telemetry': <String, dynamic>{}};
    }
    try {
      final ts = DateTime.now().millisecondsSinceEpoch;
      final url = Uri.parse(
        '$baseUrl/api/positions/$vehicleId/history?limit=$limit&_t=$ts',
      );
      var response =
          await http.get(url, headers: _headers).timeout(requestTimeout);
      if (response.statusCode == 401 && token != null) {
        token = null;
        response =
            await http.get(url, headers: _headers).timeout(requestTimeout);
      }
      if (response.statusCode == 200) {
        final data = jsonDecode(response.body) as Map<String, dynamic>;
        if (data['success'] == true) {
          final history = (data['history'] as List? ?? [])
              .map((e) => e as Map<String, dynamic>)
              .toList();
          if (history.isEmpty) {
            final lastPos = data['lastPosition'] as Map<String, dynamic>? ??
                await getLatestPosition(vehicleId);
            if (lastPos != null) {
              history.add(lastPos);
            }
          }
          return {
            'history': history,
            'telemetry':
                (data['telemetry'] as Map<String, dynamic>?) ?? <String, dynamic>{},
          };
        }
      }
      return null;
    } catch (e) {
      debugPrint('Error getTrackingBundle: $e');
      return null;
    }
  }

  static Future<bool> turnOffBuzzer(int vehicleId) =>
      _sendVehicleControl(vehicleId, 'buzzer-off');

  static Future<bool> testBuzzer(int vehicleId) =>
      _sendVehicleControl(vehicleId, 'buzzer-test');

  static Future<bool> findBike(int vehicleId) =>
      _sendVehicleControl(vehicleId, 'find-bike');

  static Future<bool> setParkingMode(int vehicleId, bool enabled) =>
      _sendVehicleControl(vehicleId, 'parking-mode', {'enabled': enabled});

  static Future<bool> setSpeedLimit(int vehicleId, double limitKmh) =>
      _sendVehicleControl(vehicleId, 'speed-limit', {'limitKmh': limitKmh});

  static Future<bool> resetOilService(int vehicleId) =>
      _sendVehicleControl(vehicleId, 'reset-oil');

  static Future<bool> resetOdometer(int vehicleId) =>
      _sendVehicleControl(vehicleId, 'reset-odo');

  static Future<bool> simulateOil2000Km(int vehicleId, {double km = 2000}) =>
      _sendVehicleControl(vehicleId, 'simulate-oil', {'km': km});

  static Future<bool> setShakeSensitivity(
    int vehicleId, {
    required double thresholdG,
    required double tiltDeg,
    double? zeroTiltDeg,
  }) {
    final payload = <String, dynamic>{
      'thresholdG': thresholdG,
      'tiltDeg': tiltDeg,
    };
    if (zeroTiltDeg != null) {
      payload['zeroTiltDeg'] = zeroTiltDeg;
    }
    return _sendVehicleControl(
      vehicleId,
      'shake-sensitivity',
      payload,
    );
  }

  static Future<bool> simulateShake(
    int vehicleId, {
    double impactG = 1.68,
    double tiltDeg = 19.5,
  }) =>
      _sendVehicleControl(
        vehicleId,
        'simulate-shake',
        {'impactG': impactG, 'tiltDeg': tiltDeg},
      );

  static Future<bool> simulateMove40m(
    int vehicleId, {
    double distanceM = 42.0,
  }) =>
      _sendVehicleControl(
        vehicleId,
        'simulate-move',
        {'distanceM': distanceM},
      );

  static bool resetLocalPassword({
    required String username,
    required String newPassword,
  }) {
    final cleanUser = username.trim().toLowerCase();
    for (final u in _localUsers) {
      if (u['username'].toString().toLowerCase() == cleanUser) {
        u['password'] = newPassword;
        return true;
      }
    }
    return false;
  }

  static Future<bool> clearPositionHistory(int vehicleId) async {
    if (useLocalDatabase) {
      _localPositions[vehicleId] = [];
      return true;
    }
    try {
      final url = Uri.parse('$baseUrl/api/vehicles/$vehicleId/history');
      final response =
          await http.delete(url, headers: _headers).timeout(requestTimeout);
      if (response.statusCode == 200) {
        final data = jsonDecode(response.body) as Map<String, dynamic>;
        return data['success'] == true;
      }
      return false;
    } catch (e) {
      debugPrint('Error clearPositionHistory: $e');
      return false;
    }
  }
}
